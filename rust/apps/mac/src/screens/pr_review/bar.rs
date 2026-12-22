//! The bar under a pull request: the user's own buttons, the form that ends a review, and the merge button. One button
//! is filled at a time.

use clawban_domain::pr::PrState;
use clawban_domain::pr::action::{Context, expand, preview};
use clawban_domain::pr::ids::PrId;
use clawban_engine::command::SettingsCommand;
use clawban_engine::outbound::GitHubAct;
use clawban_integrations::github::review::{MergeMethod, Verdict};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, rule, segmented};
use clawban_store::settings::{MergeMethod as SavedMethod, ReviewAction, ReviewSettings};
use rune::{El, Key, KeyEvent, PopupItem, PopupMenu, Tx, col, el, row};

use super::act::{Asked, OwnButton};
use super::parts::{Page, long_field, semibold};
use super::rules::{self, Cta, counted};
use super::state::{ARMED_FOR, Form, Note, Pull};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// This many of the user's buttons stand in the bar; the rest are in a menu.
const INLINE: usize = 3;
/// The room the review and merge buttons take, and one of the user's.
const ENDS: f32 = 240.0;
const BUTTON: f32 = 100.0;
/// The form's choices and its button need this much to stand side by side.
const ONE_LINE: f32 = 560.0;
/// In less than this, "Request changes" is cut short.
const LONG_WORDS: f32 = 420.0;
pub const SUMMARY: &str = "review-summary";
const VERDICT: &str = "What your review says";
pub const OPEN_FORM: &str = "review-form-open";

pub const fn method(saved: SavedMethod) -> MergeMethod {
    match saved {
        SavedMethod::Squash => MergeMethod::Squash,
        SavedMethod::Merge => MergeMethod::Merge,
        SavedMethod::Rebase => MergeMethod::Rebase,
    }
}

/// The icon a button of the user's has: a terminal, unless it is one there is.
pub fn symbol(name: Option<&str>) -> &'static rune::Icon {
    let icon = name.map(str::trim).filter(|name| !name.is_empty());
    let icon = icon.map(icons::named);
    icon.filter(|icon| icon.name != icons::PLACEHOLDER.name)
        .unwrap_or(&icons::TERMINAL)
}

pub fn view(page: &Page<'_>) -> El {
    let (theme, p, pull) = (page.theme, &page.theme.p, page.pull);
    let actions = rules::actions(
        page.app.settings().review.actions.as_ref(),
        &page.shown.config,
    );
    let note = pull.note.as_ref().filter(|_| !pull.form.is_open);
    let pr = page.pr.clone();
    let note = note.map(|note| {
        banner(theme, ("review-note".to_owned(), note, ""), move |app| {
            app.pull_mut(&pr).note = None;
        })
    });
    let outcomes = pull.outcomes.iter().map(|outcome| {
        let (pr, id) = (page.pr.clone(), outcome.id.clone());
        let what = (
            format!("outcome-{id}"),
            &outcome.note,
            outcome.output.as_str(),
        );
        banner(theme, what, move |app| {
            app.pull_mut(&pr)
                .outcomes
                .retain(|outcome| outcome.id != id);
        })
    });
    let is_open = page.detail.summary.state == PrState::Open;
    let form = (pull.form.is_open && is_open).then(|| form(page));
    let ends = is_open.then(|| {
        let cta = rules::cta(page.detail, pull.form.is_open, pull.drafts.len());
        row()
            .center_y()
            .gap(8.0)
            .shrink_by(0.0)
            .child(form_button(page, cta))
            .child(merge(page, cta == Cta::Merge))
    });
    col()
        .key("review-bar")
        .role("region")
        .label("Review bar")
        .w_full()
        .shrink_by(0.0)
        .fill(p.toolbar.color())
        .children(note)
        .children(outcomes)
        .children(form)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .px(12.0)
                .py(8.0)
                .child(own_buttons(page, &actions).grow(1.0).min_w(0.0))
                .children(ends),
        )
}

fn banner(
    theme: &Theme,
    (key, note, output): (String, &Note, &str),
    close: impl Fn(&mut AppState) + 'static,
) -> El {
    let p = &theme.p;
    let (icon, ink, fill) = if note.is_error {
        (&icons::WARNING_FILL, p.red_text, p.red)
    } else {
        (&icons::CHECK_CIRCLE_FILL, p.green, p.green)
    };
    let output = (!output.is_empty()).then(|| {
        theme
            .text(output, TypeRole::Mono, ink)
            .wrap()
            .max_lines(6)
            .selectable(true)
            .max_w_full()
    });
    let close = Button::icon(&icons::XMARK, format!("Dismiss: {}", note.text))
        .help("Dismiss")
        .key(format!("{key}-close"))
        .on_press(move |app: &mut AppState, _| close(app));
    row()
        .key(key)
        .role("status")
        .live_region(rune::LiveRegion::Polite)
        .w_full()
        .gap(6.0)
        .px(12.0)
        .py(5.0)
        .center_y()
        .fill(fill.faded(0.08))
        .child(glyph(theme, icon, TypeRole::Meta, ink).shrink_by(0.0))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    semibold(theme, &note.text, TypeRole::Meta, ink)
                        .wrap()
                        .max_lines(3),
                )
                .children(output),
        )
        .child(close.build(theme))
}

fn context(page: &Page<'_>) -> Context {
    context_of(page.pr, page.pull)
}

/// What a button's command can mention. Branches and title are empty until the pull request was read.
fn context_of(pr: &PrId, pull: &Pull) -> Context {
    let detail = pull.detail.as_ref();
    let text = |of: fn(&clawban_integrations::github::review::PrDetail) -> &String| {
        detail.map(of).cloned().unwrap_or_default()
    };
    Context {
        pr: pr.clone(),
        head: text(|d| &d.head),
        base: text(|d| &d.base),
        title: text(|d| &d.summary.title),
    }
}

/// How many of the user's buttons stand in a bar this wide.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a handful of buttons"
)]
pub fn inline(count: usize, width: f32) -> usize {
    let slots = ((width - ENDS) / BUTTON).max(1.0) as usize;
    let most = if count > slots { slots - 1 } else { slots };
    most.min(INLINE)
}

fn own_buttons(page: &Page<'_>, actions: &[ReviewAction]) -> El {
    let theme = page.theme;
    let running = &page.pull.running;
    let context = context(page);
    let inline = inline(actions.len(), page.width);
    let first = actions.iter().take(inline).map(|action| {
        let is_running = running.contains(&action.id);
        let (pr, pressed) = (page.pr.clone(), action.clone());
        Button::secondary(&action.title)
            .key(format!("review-action-{}", action.id))
            .leading(symbol(action.symbol.as_deref()))
            .busy(is_running)
            .disabled(is_running)
            .help(preview(&action.command, &context))
            .on_press(move |app: &mut AppState, tx| app.run_review_action(&pr, &pressed, tx))
            .build(theme)
    });
    let rest = actions.get(inline..).filter(|rest| !rest.is_empty());
    let menu = rest.map(|rest| {
        let (rest, pr) = (rest.to_vec(), page.pr.clone());
        Button::secondary("Actions")
            .key("review-actions-more")
            .leading(&icons::TERMINAL)
            .on_press(move |_: &mut AppState, tx| {
                let items = rest.iter().map(|a| PopupItem::new(&a.id, &a.title));
                let (rest, pr) = (rest.clone(), pr.clone());
                let picked = move |app: &mut AppState, picked: Option<&str>, tx: &mut Tx| {
                    let action = rest
                        .iter()
                        .find(|action| Some(action.id.as_str()) == picked);
                    if let Some(action) = action {
                        app.run_review_action(&pr, action, tx);
                    }
                };
                tx.popup_menu(PopupMenu::new().items(items), "review-actions-more", picked);
            })
            .build(theme)
    });
    row()
        .center_y()
        .gap(8.0)
        .clip_x()
        .children(first)
        .children(menu)
}

fn form_button(page: &Page<'_>, cta: Cta) -> El {
    let (theme, pull) = (page.theme, page.pull);
    let drafts = pull.drafts.len();
    let is_open = pull.form.is_open;
    let button = if drafts > 0 && !is_open {
        let words = format!("Submit Review ({drafts})");
        let help = format!("Review and submit {}", counted(drafts, "pending comment"));
        Button::primary(words)
            .leading(&icons::BUBBLE_TEXT)
            .help(help)
    } else {
        let words = if is_open { "Hide Review" } else { "Review" };
        let button = if cta == Cta::Review {
            Button::primary(words)
        } else {
            Button::secondary(words)
        };
        button.leading(&icons::BUBBLE_TEXT).selected(is_open)
    };
    let pr = page.pr.clone();
    let toggle = move |app: &mut AppState, tx: &mut Tx| {
        let form = &mut app.pull_mut(&pr).form;
        form.is_open = !form.is_open;
        if form.is_open {
            tx.focus_when_shown(SUMMARY, true);
        }
    };
    button.key(OPEN_FORM).on_press(toggle).build(theme)
}

/// What can be said. Nobody approves their own.
fn verdicts(page: &Page<'_>) -> &'static [(Verdict, &'static str)] {
    const ALL: [(Verdict, &str); 3] = [
        (Verdict::Comment, "Comment"),
        (Verdict::Approve, "Approve"),
        (Verdict::RequestChanges, "Request changes"),
    ];
    let author = page.detail.summary.author.as_ref();
    let is_own = author.is_some_and(|author| author.login == page.detail.viewer);
    if is_own { &ALL[..1] } else { &ALL }
}

impl Pull {
    /// GitHub takes an approval without a word, but nothing else.
    fn can_submit(&self) -> bool {
        let has_words = !self.drafts.is_empty() || !self.form.summary.text.trim().is_empty();
        !self.is_busy && (has_words || self.form.verdict == Verdict::Approve)
    }
}

fn form(page: &Page<'_>) -> El {
    let (theme, p, pull) = (page.theme, &page.theme.p, page.pull);
    let (closes, edits, sends, presses) = (
        page.pr.clone(),
        page.pr.clone(),
        page.pr.clone(),
        page.pr.clone(),
    );
    let close = Button::icon(&icons::XMARK, "Close review form")
        .key("review-form-close")
        .on_press(move |app: &mut AppState, tx| {
            app.pull_mut(&closes).form.is_open = false;
            tx.focus(OPEN_FORM, true);
        });
    let field = long_field(
        theme,
        (SUMMARY, "Review summary"),
        &pull.form.summary,
        (3, 8),
        move |app| &mut app.pull_mut(&edits).form.summary,
        move |app, tx| app.submit_review(&sends, tx),
    );
    let drafts = pull.drafts.iter().enumerate().map(|(at, draft)| {
        let remove = Button::icon(&icons::TRASH, format!("Remove pending comment {}", at + 1))
            .help("Remove pending comment")
            .key(format!("form-draft-{at}"))
            .on_press(move |app: &mut AppState, _| app.drop_draft(at));
        let place = format!("{}:{}", draft.path, draft.line);
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(glyph(
                theme,
                &icons::BUBBLE_TEXT,
                TypeRole::Micro,
                p.text_faint,
            ))
            .child(
                theme
                    .text(place, TypeRole::Mono, p.text_dim)
                    .truncate()
                    .max_w(320.0),
            )
            .child(
                theme
                    .text(&draft.body, TypeRole::Meta, p.text_dim)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(remove.build(theme))
    });
    let choices = verdicts(page);
    let words = choices.iter().map(|(verdict, words)| match verdict {
        Verdict::RequestChanges if page.width < LONG_WORDS => "Changes",
        _ => *words,
    });
    let words: Vec<&str> = words.collect();
    let picked = choices
        .iter()
        .position(|(verdict, _)| *verdict == pull.form.verdict);
    let of = page.pr.clone();
    let picker = segmented(
        theme,
        VERDICT,
        &words,
        picked.unwrap_or(0),
        move |app: &mut AppState, index, _: &mut Tx| {
            if let Some((verdict, _)) = choices.get(index) {
                app.pull_mut(&of).form.verdict = *verdict;
            }
        },
    );
    let submit = Button::primary("Submit Review")
        .key("review-submit")
        .shortcut("⌘⏎")
        .busy(pull.is_busy)
        .disabled(!pull.can_submit())
        .on_press(move |app: &mut AppState, tx| app.submit_review(&presses, tx));
    let error = pull.note.as_ref().filter(|note| note.is_error).map(|note| {
        theme
            .text(&note.text, TypeRole::Meta, p.red_text)
            .role("status")
            .wrap()
            .max_lines(3)
    });
    let picker = row().child(picker);
    let submit = row().child(el().grow(1.0)).child(submit.build(theme));
    let send = if page.width < ONE_LINE {
        col().gap(8.0).child(picker).child(submit.w_full())
    } else {
        row().center_y().child(picker).child(submit.grow(1.0))
    };
    let send = send.w_full();
    let anywhere = page.pr.clone();
    let inner = col()
        // The field takes ⌘Return itself. This is for the rest of the form.
        .on_key(move |app: &mut AppState, event: &KeyEvent, tx| {
            let is_send = event.key == Key::Enter && event.mods.cmd;
            if is_send {
                app.submit_review(&anywhere, tx);
            }
            is_send
        })
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .fill(p.column.color())
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    semibold(theme, "Finish your review", TypeRole::Meta, p.text).role("heading"),
                )
                .child(el().grow(1.0))
                .child(close.build(theme)),
        )
        .child(field)
        .children(drafts)
        .child(send)
        .children(error);
    col()
        .key("review-form")
        .role("group")
        .label("Finish your review")
        .w_full()
        .child(inner)
        .child(rule(theme))
}

/// The first press arms it and the second one merges. The arrow picks how.
fn merge(page: &Page<'_>, is_primary: bool) -> El {
    let (theme, p, detail) = (page.theme, &page.theme.p, page.detail);
    let is_blocked = rules::is_merge_blocked(detail);
    let as_admin = is_blocked && detail.can_merge_as_admin;
    let can_merge = !is_blocked || as_admin;
    let is_armed = page.pull.armed_until.is_some();
    let tint = if as_admin { p.red_text } else { p.green };
    let ink = match (is_primary, can_merge) {
        (true, _) => p.green.contrasting_foreground(),
        (false, false) => p.text_faint,
        (false, true) if as_admin || is_armed => tint,
        (false, true) => p.text,
    };
    let method = method(page.app.settings().review.merge_method);
    let words = if is_armed {
        let admin = if as_admin { "admin " } else { "" };
        format!("Confirm: {admin}{}", method.title().to_lowercase())
    } else if as_admin {
        "Merge (admin)".to_owned()
    } else {
        "Merge".to_owned()
    };
    let help = if can_merge {
        "Merge with the method chosen by the arrow".to_owned()
    } else {
        let state = format!("{:?}", detail.merge_state).to_lowercase();
        format!("GitHub says this can't be merged yet ({state})")
    };
    let is_off = !can_merge || page.pull.is_busy;
    let pr = page.pr.clone();
    let mut press = ring(theme, row())
        .key("review-merge")
        .role("button")
        .label(words.clone())
        .help(help)
        .disabled(is_off)
        .center_y()
        .gap(5.0)
        .px(10.0)
        .py(4.5)
        .radius(radius::MD)
        .child(glyph(theme, &icons::MERGE, TypeRole::Meta, ink))
        .child(semibold(theme, words, TypeRole::Meta, ink));
    if !is_off {
        press = press
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| app.press_merge(&pr, tx));
    }
    let pick = ring(theme, row())
        .key("review-merge-method")
        .role("button")
        .label(format!("How to merge: {}", method.title()))
        .help("How to merge")
        .focusable(true)
        .press_on_return()
        .on_press(|app: &mut AppState, tx: &mut Tx| app.open_merge_methods(tx))
        .center_y()
        .px(7.0)
        .py(4.5)
        .radius(radius::MD)
        .child(glyph(theme, &icons::CHEVRON_DOWN, TypeRole::Micro, ink));
    let (fill, border) = merge_frame(theme, (is_primary, is_armed), can_merge, as_admin);
    row()
        .shrink_by(0.0)
        .center_y()
        .radius(radius::MD)
        .fill(fill.color())
        .border(1.0, border.color())
        .opacity(if can_merge { 1.0 } else { 0.55 })
        .child(press)
        .child(el().w(1.0).h(14.0).fill(if is_primary {
            ink.faded(0.35)
        } else {
            border.color()
        }))
        .child(pick)
}

fn merge_frame(
    theme: &Theme,
    (is_primary, is_armed): (bool, bool),
    can_merge: bool,
    as_admin: bool,
) -> (ThemeColor, ThemeColor) {
    let p = &theme.p;
    if is_primary {
        return (p.green, p.green);
    }
    let tint = if as_admin { p.red } else { p.green };
    let border = if can_merge && (is_armed || as_admin) {
        tint
    } else {
        p.hairline_strong
    };
    let fill = if is_armed { p.selection_fill } else { p.card };
    (fill, border)
}

impl AppState {
    /// Runs a button of the user's for a pull request. Its command only refers to the pull request's values, which it
    /// gets as environment variables.
    pub(super) fn run_review_action(&mut self, pr: &PrId, action: &ReviewAction, tx: &mut Tx) {
        let command = expand(&action.command, &context_of(pr, self.pull_mut(pr)));
        let button = OwnButton {
            id: action.id.clone(),
            title: action.title.clone(),
        };
        let act = GitHubAct::RunAction {
            pr: pr.clone(),
            command,
        };
        let what = Asked::of_button(button, act);
        self.act_on_pull(pr, what, |_, _| {}, tx);
    }

    pub(super) fn submit_review(&mut self, pr: &PrId, tx: &mut Tx) {
        let pull = self.pull_mut(pr);
        let Some(detail) = &pull.detail else { return };
        if !pull.can_submit() {
            return;
        }
        let what = GitHubAct::SubmitReview {
            pr: pr.clone(),
            head_sha: detail.head_sha.clone(),
            verdict: pull.form.verdict,
            summary: pull.form.summary.text.trim().to_owned(),
            comments: pull.drafts.clone(),
        };
        let (of, went) = (pr.clone(), pull.drafts.clone());
        let sent = move |app: &mut Self, _: &mut Tx| {
            let pull = app.pull_mut(&of);
            pull.form = Form::default();
            // One written in the meantime waits for the next review.
            pull.drafts.retain(|draft| !went.contains(draft));
        };
        self.act_on_pull(pr, what, sent, tx);
    }

    fn press_merge(&mut self, pr: &PrId, tx: &mut Tx) {
        let method = method(self.settings().review.merge_method);
        let pull = self.pull_mut(pr);
        if pull.armed_until.take().is_none() {
            let until = tx.clock() + ARMED_FOR;
            pull.armed_until = Some(until);
            tx.wake_at(until);
            return;
        }
        let as_admin = pull
            .detail
            .as_ref()
            .is_some_and(|detail| rules::is_merge_blocked(detail) && detail.can_merge_as_admin);
        let what = GitHubAct::Merge {
            pr: pr.clone(),
            method,
            as_admin,
        };
        self.act_on_pull(pr, what, |_, _| {}, tx);
    }

    fn open_merge_methods(&mut self, tx: &mut Tx) {
        const ALL: [(&str, SavedMethod); 3] = [
            ("squash", SavedMethod::Squash),
            ("merge", SavedMethod::Merge),
            ("rebase", SavedMethod::Rebase),
        ];
        let now = self.settings().review.merge_method;
        let item = |(id, saved): (&str, SavedMethod)| {
            PopupItem::new(id, method(saved).title()).checked(saved == now)
        };
        let menu = PopupMenu::new().items(ALL.map(item));
        tx.popup_menu(menu, "review-merge-method", |app: &mut Self, picked, tx| {
            let picked = ALL.iter().find(|(id, _)| Some(*id) == picked);
            if let Some((_, merge_method)) = picked {
                let review = ReviewSettings {
                    merge_method: *merge_method,
                    ..app.settings().review.clone()
                };
                app.apply(SettingsCommand::Review(Box::new(review)), tx);
            }
        });
    }
}
