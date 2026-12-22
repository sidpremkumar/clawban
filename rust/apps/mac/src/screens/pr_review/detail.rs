//! One pull request: what it is, how its checks and reviewers stand, and its conversation or its files.

use clawban_domain::time::Timestamp;
use clawban_engine::command::ReviewEdit;
use clawban_engine::outbound::GitHubAct;
use clawban_integrations::github::review::{Check, CheckOutcome, WorkflowRun};
use clawban_kit::effects::spinner;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, ErrorState, LoadingState, mono_badge, rule, workspace_header};
use rune::{El, Icon, ScrollSpec, Tx, col, el, row};

use super::parts::{Page, avatar, lit, pill, semibold, state_of, verdict_pill};
use super::rules::{self, Verdicts};
use super::state::Tab;
use super::{bar, conversation, files, reviewers, words};
use crate::screens::prs::advice;
use crate::screens::prs::github::Trouble;
use crate::screens::prs::parts::{drawn, label_chip, size, state_mark};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The tab that is on: where the keyboard goes from the queue.
pub const TABS: &str = "review-tab-on";
/// From this width on, the branches and the size of the change stand beside the tabs.
const ROOMY: f32 = 520.0;
/// How long the link button says that it copied.
const COPIED_FOR: f64 = 1.2;

pub fn ago(at: Option<Timestamp>, now: Timestamp) -> String {
    at.map_or_else(String::new, |at| rules::short_ago(at, now))
}

pub fn view(page: &Page<'_>) -> El {
    let theme = page.theme;
    let body = match page.pull.tab {
        Tab::Conversation => conversation::view(page),
        Tab::Files => files::view(page),
    };
    col()
        .w_full()
        .h_full()
        .child(title(page))
        .child(about(page))
        .child(rule(theme))
        .child(strip(page))
        .child(rule(theme))
        .child(el().w_full().grow(1.0).min_h(0.0).child(body))
        .child(rule(theme))
        .child(bar::view(page))
}

pub fn loading(theme: &Theme) -> El {
    let skeleton = LoadingState::Skeleton {
        label: "Reading the pull request".to_owned(),
        rows: 6,
        row_height: 60.0,
        width: 640.0,
    };
    el().padding(20.0).child(skeleton.build(theme))
}

pub fn failed(app: &AppState, theme: &Theme, why: &Trouble) -> El {
    let again =
        Button::secondary("Try Again")
            .key("review-retry")
            .on_press(|app: &mut AppState, tx| {
                if let Some(pr) = app.review_board().and_then(|s| app.review_pull(&s)) {
                    app.read_pull(&pr, tx);
                }
            });
    ErrorState::new("Couldn't read the pull request")
        .reason(advice(app, why))
        .retry(again)
        .build(theme)
}

fn title(page: &Page<'_>) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let s = &page.detail.summary;
    let is_copied = page.app.reviews().is_some_and(|r| r.copied_until.is_some());
    let shows_chat = !page.shown.config.chat_hidden;
    let leading = [
        state_mark(theme, state_of(s)),
        theme
            .text(&s.title, TypeRole::Title, p.text)
            .role("heading")
            .truncate()
            .shrink()
            .min_w(0.0)
            .help(s.title.clone()),
        theme
            .strong(format!("#{}", s.id.number), TypeRole::Mono, p.text_faint)
            .shrink_by(0.0),
    ];
    let busy = page.pull.is_reading.then(|| {
        row()
            .role("status")
            .label("Reading the pull request")
            .busy(true)
            .shrink_by(0.0)
            .child(spinner(p.text_dim.color(), theme.t.scaled(10.0), 1.5))
    });
    let (link, open) = (page.pr.url(), page.pr.url());
    let icon = if is_copied {
        &icons::CHECKMARK
    } else {
        &icons::LINK
    };
    let mut copy = Button::icon(icon, "Copy the link")
        .key("review-copy")
        .on_press(move |app: &mut AppState, tx| {
            tx.copy(link.clone());
            let until = tx.clock() + COPIED_FOR;
            app.reviews_mut().copied_until = Some(until);
            tx.wake_at(until);
        });
    if is_copied {
        copy = copy.tint(p.green);
    }
    let open = Button::icon(&icons::OPEN_OUT, "Open on GitHub")
        .key("review-open")
        .on_press(move |app: &mut AppState, tx| app.open_on_github(&open, tx));
    let words = if shows_chat {
        "Hide the chat"
    } else {
        "Talk through this PR with T3"
    };
    let chat = Button::icon(&icons::SPLIT, words)
        .key("review-chat")
        .selected(shows_chat)
        .on_press(move |app: &mut AppState, tx| {
            app.edit_review(ReviewEdit::ChatHidden(shows_chat), tx);
            app.read_review_chat(tx);
        });
    let buttons = [copy, open, chat].map(|button| button.build(theme));
    workspace_header(theme, leading, busy.into_iter().chain(buttons))
}

/// Who wants what merged where, and the way between the conversation and the files.
fn about(page: &Page<'_>) -> El {
    let (theme, p, d) = (page.theme, &page.theme.p, page.detail);
    let s = &d.summary;
    let state = drawn(state_of(s));
    let author = s.author.as_ref().map_or("unknown", |a| a.login.as_str());
    let mut branch = d.head.clone();
    // The end of a long branch says more than its beginning.
    if branch.chars().count() > 34 {
        let skipped = branch.chars().count() - 31;
        let end: String = branch.chars().skip(skipped).collect();
        branch = format!("…{end}");
    }
    let updated = ago(s.updated_at, page.now);
    let updated = (!updated.is_empty() && page.width > 560.0).then(|| {
        theme
            .text(updated, TypeRole::Mono, p.text_faint)
            .shrink_by(0.0)
    });
    let who = semibold(theme, author, TypeRole::Meta, p.text);
    // Without the room for them, the branches are only in the tooltip.
    let branches = (page.width >= ROOMY).then(|| {
        [
            mono_badge(theme, branch, None)
                .shrink()
                .min_w(0.0)
                .help(d.head.clone()),
            glyph(theme, &icons::ARROW_RIGHT, TypeRole::Micro, p.text_faint).shrink_by(0.0),
            mono_badge(theme, d.base.clone(), None).shrink_by(0.0),
        ]
    });
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(7.0)
        .px(12.0)
        .py(4.0)
        .min_h(theme.t.scaled(32.0))
        .clip_soft(0.0)
        .child(pill(theme, state.label(), None, state.ink(theme)))
        .child(avatar(theme, s.author.as_ref(), 16.0))
        .child(
            who.truncate()
                .shrink()
                .min_w(0.0)
                .help(format!("{author}: {} → {}", d.head, d.base)),
        )
        .children(branches.into_iter().flatten())
        .children(verdict_pill(theme, s.review))
        .children(updated)
        .child(el().grow(1.0).min_w(4.0))
        .child(tabs(page))
}

fn tabs(page: &Page<'_>) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let s = &page.detail.summary;
    let on = page.pull.tab;
    let count = match page.pull.files.len() {
        0 => s.changed_files.to_string(),
        count => count.to_string(),
    };
    let tab = |tab: Tab, words: String, more: Vec<El>| {
        let is_on = tab == on;
        let name = match tab {
            Tab::Conversation => "Conversation",
            Tab::Files => "Files",
        };
        let ink = if is_on { p.text } else { p.text_dim };
        let key = if is_on { TABS } else { "review-tab-off" };
        lit(theme, ring(theme, row()), is_on)
            .key(key)
            .role("tab")
            .label(words)
            .checked(is_on)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.show_review_tab(tab, tx);
                tx.focus(TABS, true);
            })
            .center_y()
            .gap(4.0)
            .px(8.0)
            .py(3.0)
            .radius(radius::SM)
            .child(theme.strong(name, TypeRole::Meta, ink))
            .children(more)
    };
    let more = vec![
        theme.text(count.clone(), TypeRole::Mono, p.text_faint),
        size(theme, s.additions, s.deletions),
    ];
    let more = if page.width >= ROOMY {
        more
    } else {
        Vec::new()
    };
    let words = format!(
        "Files, {count}, {} added, {} removed",
        s.additions, s.deletions
    );
    row()
        .role("tablist")
        .label("Conversation or files")
        .shrink_by(0.0)
        .gap(2.0)
        .padding(2.0)
        .radius(radius::MD)
        .fill(p.ink().faded(if p.dark { 0.05 } else { 0.04 }))
        .border(1.0, p.hairline.color())
        .child(tab(
            Tab::Conversation,
            "Conversation".to_owned(),
            Vec::new(),
        ))
        .child(tab(Tab::Files, words, more))
}

/// "✗2", in the colour of what it counts.
fn tally(theme: &Theme, mark: &str, count: usize, ink: ThemeColor) -> Option<El> {
    (count > 0).then(|| theme.strong(format!("{mark}{count}"), TypeRole::Mono, ink))
}

fn strip(page: &Page<'_>) -> El {
    let (theme, p, d) = (page.theme, &page.theme.p, page.detail);
    let is_open = page.pull.strip_is_open;
    let faint = |text: &str| {
        theme
            .text(text, TypeRole::Mono, p.text_faint)
            .shrink_by(0.0)
    };
    let count = |outcome| d.count(outcome);
    let (failed, pending) = (count(CheckOutcome::Failed), count(CheckOutcome::Pending));
    let (passed, skipped) = (count(CheckOutcome::Passed), count(CheckOutcome::Skipped));
    let only_skipped = if failed + pending + passed == 0 {
        skipped
    } else {
        0
    };
    let checks: Vec<El> = if d.checks.is_empty() {
        vec![faint("—")]
    } else {
        [
            tally(theme, "✗", failed, p.red_text),
            tally(theme, "…", pending, p.amber_text),
            tally(theme, "✓", passed, p.green),
            tally(theme, "−", only_skipped, p.text_faint),
        ]
        .into_iter()
        .flatten()
        .collect()
    };
    let verdicts = Verdicts::of(&d.reviewers);
    let said = verdicts.approved + verdicts.changes + verdicts.requested;
    let only_commented = if said == 0 { verdicts.commented } else { 0 };
    let reviews: Vec<El> = if verdicts.total() == 0 {
        vec![faint("0")]
    } else {
        [
            tally(theme, "✓", verdicts.approved, p.green),
            tally(theme, "!", verdicts.changes, p.red_text),
            tally(theme, "…", verdicts.requested, p.amber_text),
            tally(theme, "", only_commented, p.text_dim),
        ]
        .into_iter()
        .flatten()
        .collect()
    };
    let labels = &d.summary.labels;
    let more = labels.len().saturating_sub(3);
    let shown_labels = (!labels.is_empty()).then(|| {
        row()
            .center_y()
            .gap(4.0)
            .shrink()
            .min_w(0.0)
            .clip_soft(0.0)
            .child(faint("·"))
            .children(labels.iter().take(3).map(|label| label_chip(theme, label)))
            .children((more > 0).then(|| faint(&format!("+{more}"))))
    });
    let mark = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let help = if is_open {
        "Collapse CI, reviewers and labels"
    } else {
        "Expand CI checks, reviewers and labels"
    };
    let summary = format!(
        "CI: {failed} failing, {pending} pending, {passed} passed. Reviews: {} approved, {} asked for changes, \
         {} asked to review. {help}",
        verdicts.approved, verdicts.changes, verdicts.requested
    );
    let pr = page.pr.clone();
    let summary = ring(theme, row())
        .key("review-strip")
        .role("button")
        .label(summary)
        .help(help)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let pull = app.pull_mut(&pr);
            pull.strip_is_open = !pull.strip_is_open;
        })
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .child(faint("CI"))
        .children(checks)
        .child(glyph(theme, mark, TypeRole::Micro, p.text_faint).shrink_by(0.0))
        .child(faint("·"))
        .child(faint("Rev"))
        .children(reviews)
        .children(shown_labels);
    let pr = page.pr.clone();
    let again = Button::icon(&icons::ARROW_CLOCKWISE, "Read the checks again")
        .key("review-checks-refresh")
        .on_press(move |app: &mut AppState, tx| app.read_pull(&pr, tx));
    let bar = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .px(12.0)
        .min_h(theme.t.scaled(28.0))
        .fill(p.column.faded(if p.dark { 0.55 } else { 0.45 }))
        .child(summary)
        .child(again.build(theme));
    col()
        .w_full()
        .shrink_by(0.0)
        .child(bar)
        .children(is_open.then(|| expanded(page)))
}

const fn rank(outcome: CheckOutcome) -> u8 {
    match outcome {
        CheckOutcome::Failed => 0,
        CheckOutcome::Pending => 1,
        CheckOutcome::Passed => 2,
        CheckOutcome::Skipped => 3,
    }
}

fn expanded(page: &Page<'_>) -> El {
    let (theme, p, d) = (page.theme, &page.theme.p, page.detail);
    let labels = &d.summary.labels;
    let all_labels = (labels.len() > 3).then(|| {
        row()
            .w_full()
            .center_y()
            .gap(5.0)
            .flex_wrap()
            .child(theme.text("Labels", TypeRole::Micro, p.text_faint))
            .children(labels.iter().map(|label| label_chip(theme, label)))
    });
    let mut checks: Vec<(usize, &Check)> = d.checks.iter().enumerate().collect();
    checks.sort_by_key(|(_, check)| (rank(check.outcome), check.name.as_str()));
    let checks = if checks.is_empty() {
        vec![theme.text("No CI checks reported yet.", TypeRole::Meta, p.text_faint)]
    } else {
        let rows = checks
            .into_iter()
            .map(|(at, check)| check_row(page, at, check));
        let list = col()
            .key("review-checks")
            .role("list")
            .label("Checks")
            .w_full()
            .max_h(theme.t.scaled(190.0))
            .scroll(ScrollSpec::default())
            .child(col().w_full().gap(1.0).children(rows));
        vec![rule(theme), list]
    };
    col().w_full().child(rule(theme)).child(
        col()
            .w_full()
            .gap(8.0)
            .px(12.0)
            .py(8.0)
            .fill(p.column.faded(if p.dark { 0.35 } else { 0.25 }))
            .child(reviewers::view(page))
            .children(all_labels)
            .children(checks),
    )
}

fn outcome(theme: &Theme, outcome: CheckOutcome) -> (&'static Icon, ThemeColor, &'static str) {
    let p = &theme.p;
    match outcome {
        CheckOutcome::Passed => (&icons::CHECK_CIRCLE_FILL, p.green, "passed"),
        CheckOutcome::Failed => (&icons::XMARK_CIRCLE_FILL, p.red_text, "failed"),
        CheckOutcome::Pending => (&icons::CLOCK, p.amber_text, "pending"),
        CheckOutcome::Skipped => (&icons::MINUS, p.text_faint, "skipped"),
    }
}

fn check_row(page: &Page<'_>, at: usize, check: &Check) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let (icon, tint, words) = outcome(theme, check.outcome);
    let help = if check.url.is_some() {
        "Open the check (⌘-click to mention it in the chat)".to_owned()
    } else {
        check.name.clone()
    };
    let run = check.url.as_deref().and_then(WorkflowRun::of_check);
    let run = run.filter(|_| check.outcome == CheckOutcome::Failed);
    let pr = page.pr.clone();
    let rerun = run.map(|run| {
        Button::secondary("Rerun failed")
            .key(format!("check-rerun-{at}"))
            .help(format!("Rerun the failed jobs of {}", check.name))
            .disabled(page.pull.is_busy)
            .on_press(move |app: &mut AppState, tx| {
                app.act_on_pull(&pr, GitHubAct::RerunFailed(run.clone()), |_, _| {}, tx);
            })
            .build(theme)
    });
    let pressed = check.clone();
    let name = ring(theme, row())
        .key(format!("check-{at}"))
        .role("button")
        .label(format!("{}, {words}", check.name))
        .help(help)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            let is_mention = app.is_mention(|| words::of_check(&pressed), tx);
            if let Some(url) = pressed.url.as_ref().filter(|_| !is_mention) {
                app.open_text_link(url, tx);
            }
        })
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(8.0)
        .radius(radius::SM)
        .child(glyph(theme, icon, TypeRole::Meta, tint).shrink_by(0.0))
        .child(
            theme
                .text(&check.name, TypeRole::Body, p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .children(check.note.as_ref().map(|note| {
            theme
                .text(note, TypeRole::Meta, p.text_faint)
                .truncate()
                .shrink()
                .min_w(0.0)
        }))
        .children(
            check
                .is_required
                .then(|| pill(theme, "required", None, p.text_dim)),
        );
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(6.0)
        .py(3.0)
        .radius(radius::SM)
        .hover_fill(p.ink().faded(0.05))
        .child(name)
        .children(rerun)
        .children(check.took.map(|span| {
            theme
                .text(rules::took(span), TypeRole::Mono, p.text_faint)
                .shrink_by(0.0)
        }))
}

impl AppState {
    pub(super) fn show_review_tab(&mut self, tab: Tab, tx: &mut Tx) {
        let Some(pr) = self.review_board().and_then(|s| self.review_pull(&s)) else {
            return;
        };
        self.pull_mut(&pr).tab = tab;
        if tab == Tab::Files {
            self.read_files(&pr, false, tx);
        }
    }
}
